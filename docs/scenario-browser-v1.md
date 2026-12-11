# Project Echelon scenario browser

Launch with `cargo run -p ech_app` and open **Scenarios**. The Northern Italy
theatre offers two games on the same V3 map.

- **Free Play** is the recommended starting scenario. Choose Country A or
  Country B and press **Start Game**. The Country panel lets you switch sides
  during play. Both sides wait for your orders.
- **Defence of Piacenza** is the existing logistics encounter. Defend the city
  as Side A against the supply-aware opponent. The mission briefing gives
  the objective, hold duration and deadline.

Open **Developer / Legacy** for the synthetic scenario, earlier terrain versions,
feature demonstrations and regression encounters. Select an entry to inspect
its details. An unavailable package disables Start and shows the reason.
Start and Load validate the chosen map, membership, places and rivers.
**Load Game** on the main menu opens saved sessions directly. A clean clone needs
the local V3 runtime package for either featured game. [Package setup](northern-italy-v3-package.md)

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
| `italy-free-play-v1` | `free-play`, `italy-free-play-v1` |
| `italy-v3-logistics-v1` | `italy-v3-logistics`, `italy-v3-logistics-v1` |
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
| `italy-v3-rivers-v1` | `italy-v3-rivers`, `italy-v3-rivers-v1` |
| `italy-v3-supply-v1` | `italy-v3-supply`, `italy-v3-supply-v1` |
| `italy-v3-battle-groups-supply-v1` | `battle-groups-supply`, `italy-v3-battle-groups-supply-v1` |
| `italy-personnel-command-v1` | `personnel-command`, `italy-personnel-command-v1` |
| `italy-countries-v1` | `countries`, `italy-countries-v1` |

Free Play uses the V7 country save format. Its content fingerprint binds the V3
package, river rules, source configuration, country templates and starting
resources. Restore resolves that environment and resumes at the saved tick with
the selected country. Existing scenarios retain their previous fingerprints and
save formats.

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
tests. `ECH_SCENARIO_PROBE=1` exercises the rendered scenario browser and the
session replacement and return controls.

Set `ECH_SCENARIO_CAPTURE_DIRECTORY=target/river-crossing-v1/browser-native`
when running that probe to retain this milestone's captures separately from
the existing `target/scenario-menu-v2` default. The probe captures both browser
groups and asserts that an in-game open/Back cycle retains state, selected hex
and pause control.
