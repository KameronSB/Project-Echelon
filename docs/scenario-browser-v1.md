# Project Echelon Scenario Browser v1

Launch once with `cargo run -p ech_app`. **Main Menu → Scenarios → Playable**
shows the existing V2 Objective encounter and V3 Piacenza encounter. Select a
row, then **Start selected scenario**. **Load Game** remains a separate Main
Menu control and retains the existing named-save confirmation.

**Scenarios → Sandbox** exposes **Northern Italy V2 - Command sandbox**, the
existing multi-formation roster for command experiments, without adding units
to either balanced encounter. Select that row and Start to exercise Corps and
Army creation. Sandbox also contains Original, the V2 objective demo, the
preserved V3 terrain sandbox, and the single new **Northern Italy V3 - River
Crossing Sandbox v1**. The latter uses the existing roster and canonical V3
shared-side river package with crossing rules v1. Legacy options retain rivers
off or display-only behavior.

**Developer / Legacy: hidden** is the default. Toggle it to shown, then open
**Developer / Legacy** for the candidate package and all three existing V3
defence fixtures. Each row shows name, map/rules version, player authority,
purpose and availability. Selecting a row never loads its map or issues an
order. Missing package files show their reason and disable Start. A selected V3
option never substitutes V2. Full map, membership, places and canonical-river
validation still runs when Start or Load reads the chosen package.

During play, **Menu → Scenarios** opens this same browser. **Back to current
session [Esc]** preserves authoritative progress, physical and formation
selection, pending command queue, camera, pause/speed setting and drafts.
Gameplay is gated while browsing; a running session resumes its prior control
on Back. Start requests **Replace session and Start** confirmation. **Back to
Scenarios** cancels that request. The old session remains installed until the
new scenario validates. Failure retains the old session and explains the error;
successful replacement uses the existing reset boundary and starts fresh paused,
clearing old runtime Corps/Army IDs, selection, queues and presentation caches.
The existing Return to Menu discard confirmation remains available.

## Identity and compatibility

The immutable catalogue drives browser rows, CLI aliases and saved player
authority. All previous scenario IDs/aliases/save bindings remain accepted:

| Saved ID | CLI alias |
| --- | --- |
| `original` | `original` |
| `italy` | `italy` |
| `italy-encounter` | `italy-encounter` |
| `italy-objectives` | `italy-objectives` |
| `italy-candidate` | `italy-candidate` |
| `italy-v3` | `italy-v3` |
| `italy-v3-playable-v1` | `italy-v3-playable`, `italy-v3-playable-v1` |
| `italy-v3-defence-adequate` | `italy-v3-defence-adequate` |
| `italy-v3-defence-gap` | `italy-v3-defence-gap` |
| `italy-v3-defence-overextended` | `italy-v3-defence-overextended` |
| `italy-v3-rivers-v1` (new) | `italy-v3-rivers`, `italy-v3-rivers-v1` |

Only the new river scenario adds the crossing rules version and tuning to a new
content-digest domain. Existing asset/rule fingerprints and river-off save
format v1 remain unchanged. River-on saves use format v2 and bind the validated
immutable crossing index/rules. Restore reconstructs that same index from the
chosen V3 assets, verifies its binding, and restores partial movement without
reissuing scenario opening orders. Renaming a river-on snapshot to a legacy
river-off scenario fails validation.

## Bounds and evidence

Catalogue availability is cached once per process, shared across scenario
families. It reads at most 256 KiB of metadata and eight binary magic bytes per
distinct package directory, followed by bounded required-file checks. It never
builds a map, hashes a package, loads river geometry or runs a route/planner.
Opening, selecting, changing group and closing the browser reuse this cache.
Restart after restoring files to refresh process availability; Start and Load
always validate actual current files independently of these hints.

Retained-widget tests cover category visibility, disabled admission, Back and
replacement cancellation while paused/running, unchanged work diagnostics,
selection preservation, failed replacement, and a confirmed scenario switch
after complete legal Corps and Army transactions. These are Bevy interaction
tests, not OS gesture claims. `ECH_SCENARIO_PROBE=1` exercises the rendered
Main Menu → Scenarios → Sandbox → select → Start route and the existing
Original → V2 → Original lifecycle with renderer captures. Exact native run
results and broader river/hierarchy verification belong to the milestone
verification report.

Set `ECH_SCENARIO_CAPTURE_DIRECTORY=target/river-crossing-v1/browser-native`
when running that probe to retain this milestone's captures separately from
the existing `target/scenario-menu-v2` default. The probe captures both browser
groups and asserts that an in-game open/Back cycle retains state, selected hex
and pause control.
