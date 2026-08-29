# Project Echelon

Project Echelon is the development name for a top-down 3D operational wargame written in Rust. Authoritative game logic is kept independent of its Bevy presentation layer.

The public title is undecided. Current candidates are:

- Iron Echelon
- Echelon: Iron Front

These candidates are provisional and are not used in package names, stable APIs, save formats, or asset formats.

## Current status

The repository currently contains:

- A four-crate Cargo workspace with a committed dependency lockfile.
- Engine-independent micro-hex coordinates with full-range `u64` distance, checked and stably ordered neighbour/ring/radius enumeration, exact integer-rounded lines, and serialization.
- An exact deterministic partition of micro hexes into 61-cell, radius-4 macro regions, with checked coordinate-producing APIs at `i32` boundaries.
- An authoritative `ech_core` micro-hex map with ordered unique tiles, minimal terrain classes, fixed-point elevation, traversability, and a deterministic radius-10 synthetic-map generator.
- A pure-Rust `ech_sim` runtime layer with stable unit and formation identities, typed deterministic stack capacity/load/cost queries, a validated flat authoritative Order of Battle, deterministic weighted movement planning, and authoritative replace/append/clear/group-area waypoint commands with explicit results.
- Authoritative adjacent-only attack commands using exact stable-`UnitId` snapshots, monotonically allocated `CombatId` values, direct one-combat-per-target indexing, multi-axis active/reserve participation, one-hour deterministic integer combat pulses, retreat/defeat, and capacity-safe automatic advance.
- A Bevy 0.19 presentation prototype showing a radius-10 map of 331 raised flat-top hexes.
- `ech_app` converts authoritative fixed-point elevations into Bevy world heights, then renders deterministic plains, hills, and mountains with shared materials, lighting, and an angled orthographic camera.
- Operational-map camera controls for panning, zooming, rotating, immediately changing the viewing angle, dragging, and resetting the view, with bounded configuration and an effective camera floor at least 0.5 world units above the highest synthetic terrain.
- Twelve lightweight counters derived from authoritative units: eight enlarged infantry battalions place `II` inside the upper opening of their crossed infantry mark; two Regiment HQs use `HQ` plus `III`; and two Division HQs use `HQ` plus `XX`. Faction colours remain unchanged, symbol meshes are shared, and data-only formations create no map entities.
- Height-aware mouse hover, click, Shift-click, and drag-box selection against authoritative raised tile tops, with sorted same-faction unit selection, distinct tile/unit highlights, and development coordinate, elevation, and unit readouts.
- A command-oriented, collapsible OOB browser showing Force, Army, Corps, Division, and independently commandable formations, with a separate formation inspector, explicit descendant-unit selection, independent HQ selection, cached viewport rows, and `O` visibility control.
- A grand-strategy-style operational shell with the OOB at upper-left, the clock at upper-right, an inspector at lower-left, a contextual order strip at lower-centre, and optional development readouts behind `F3`.
- A 24-game-hour reachable-area display and stable route preview using authoritative 15-minute travel ticks. Validated, persistent batched route layers show connected waypoint plans without uploading empty meshes: the selected route is strongest and other locally commandable active legs remain subdued after deselection. Both factions are locally commandable in the provisional sandbox; a future ownership/intelligence policy can narrow visibility.
- A deterministic continuous simulation clock with a provisional `1 January 1935, 00:00` epoch, a 15-minute authoritative tick, pause/resume controls, five selectable speeds, a fixed-step real-time accumulator with a per-frame catch-up cap, and a compact top-right clock interface.
- An offline map-generation placeholder; GIS generation and ingestion are not implemented.
- Automated tests for full-range coordinate extremes and ordering, exact line and macro rounding, bidirectional world-space layout, map-boundary rejection, combined camera input, headless camera key/reset wiring, idle presentation updates, concrete terrain values, selection-state and material precedence, the product title, the map-generator command, calendar conversion and leap-year rules, clock tick accumulation and catch-up, clock keyboard and click controls, clock-UI map-click blocking, command-result variants, movement-order execution and blocking, contact-friction application, hostile-adjacency index maintenance, reachability-band rebuild, and the new speed mapping.

## Workspace

- `ech_core`: authoritative, deterministic domain code with no Bevy dependency, including the current synthetic map generator and map state.
- `ech_sim`: authoritative, deterministic runtime game and unit state with no Bevy dependency; it depends only on `ech_core` and `serde`.
- `ech_app`: Bevy-based 3D presentation and platform integration; it converts authoritative map and unit state into Bevy entities.
- `ech_mapgen`: offline map-generation tooling; currently a successful placeholder command.

Dependency flow is one-way: `ech_mapgen` and `ech_sim` depend on `ech_core`; `ech_app` depends on `ech_core` and `ech_sim`. `ech_core` and `ech_sim` remain independent of Bevy and presentation crates.

See [Architecture](docs/architecture.md) for the current technical boundaries and [Prototype scope](docs/prototype-scope.md) for implemented and deferred work.

## Running Project Echelon

Install Rust 1.95 or newer with Cargo, then run commands from the repository root (the directory containing this README and the root `Cargo.toml`). Cargo uses the checked-in `Cargo.lock`; a first build may take several minutes while dependencies compile.

### Launch the 3D map prototype

```bash
cargo run -p ech_app
```

This builds and runs the Bevy presentation application. It opens a window titled `Project Echelon` and renders the complete synthetic radius-10 micro-hex map plus eight battalion, two Regiment-HQ, and two Division-HQ counters. The display includes deterministic elevation, plains/hills/mountains, lighting, and an angled orthographic camera.

For 4K graphical testing on Windows, prefer a native Windows checkout and a release build so Bevy can use the hardware GPU directly. Bevy/wgpu normally chooses an available hardware backend automatically; a normal native-Windows launch does not guarantee DX12:

```powershell
cargo run --release -p ech_app
```

To request DX12 explicitly for a PowerShell session, set `WGPU_BACKEND` before launching, then remove it after the application exits:

```powershell
$env:WGPU_BACKEND = "dx12"
cargo run -p ech_app
Remove-Item Env:WGPU_BACKEND
```

If Bevy reports `llvmpipe` or warning B0006, it is using CPU software rendering rather than the GPU. This can be especially slow at fullscreen 4K even when a smaller window feels responsive.

Bevy error B0001 reports overlapping mutable ECS queries and is not a Vulkan or graphics-driver failure. Project Echelon's combat presentation uses explicit reciprocal `With`/`Without` filters for its batched-arrow and detail-panel queries; a headless application-update test validates that the system can be initialized without a query conflict.

Camera controls:

- `W`, `A`, `S`, and `D`: pan relative to the current view.
- Mouse wheel: zoom in and out.
- `Q` and `E`: rotate around the viewed map point.
- Hold `R`: immediately make the viewing angle steeper and more top-down.
- Hold `F`: immediately make the viewing angle shallower.
- Middle-mouse drag: pan by dragging the map.
- `Home`: restore the startup view.

The optional `F3` development overlay reports camera pitch and other technical diagnostics. Pitch is clamped from 25 degrees to 75 degrees; startup and `Home` reset use the configured maximum.

Selection controls:

- Move the pointer over the map: highlight the nearest in-bounds micro hex in gold.
- Left click an occupied hex: select both the hex and its authoritative occupant; the counter receives a yellow highlight.
- Friendly stacks hold four provisional stack points in stable `UnitId` order; both Battalions and HQs currently cost one point. Enemy co-occupancy is prohibited. One representative counter is rendered, prioritising selected units, then the primary selection, combat units, HQs, and stable `UnitId`; stacks show a pale high-contrast black `load/capacity` badge. The stack tray retains every occupant for explicit selection.
- Left click an empty valid hex: select the hex and clear unit selection.
- Shift-left-click a same-faction unit: add or remove it without disturbing the rest of the selection. Opposing factions never coexist in one selection.
- Drag with the left button and release: select projected on-map counters inside the box. Shift-drag adds matching same-faction units. Small pointer motion remains a click.
- Move or click beyond the generated radius-10 map: reject the coordinate; clicking clears the selection.
- Press `F3` to show or hide selected-coordinate, unit, camera, route, and command diagnostics.

Order of Battle controls:

- Press `O` to show or hide the OOB panel.
- Click the disclosure area on a formation row to expand or collapse it.
- Command mode follows the current operational hierarchy and normally shows Force, Army, Corps, Division, and independently commandable subordinates. Use the header's `[DETAIL]` control for the full administrative hierarchy.
- Click a formation label to select and inspect that formation. This does not alter selected units or issue a command.
- Use `[SELECT N UNITS]` in the contextual order strip to replace unit selection with deterministic descendant battalions; Shift-click the control adds compatible descendants.
- Click a formation's `[HQ]` area to select its on-map HQ independently. HQ selection does not change formation selection, and selecting descendants does not implicitly include the HQ.
- Selecting an HQ, or focusing a formation with an HQ, draws one batched dotted command overlay to the battalions that currently report through that formation. Effective operational parentage is used, so detached Regiments are not shown under their former Division HQ.
- OOB, inspector, order-strip, and clock clicks are consumed by the UI and do not select or order the map beneath them.

Movement orders:

- Select a unit to show informational reachability-band outlines at 12 hours (cyan) and 24 hours (amber). These bands do not limit movement orders.
- Hover a reachable coordinate to preview a raised deterministic arrow route and display its travel ticks plus formatted game hours/minutes.
- Hover an occupied, invalid, or unreachable coordinate to receive an unavailable indication instead of a false route.
- Right-click any reachable valid empty coordinate on the loaded map to replace the remaining plan; Shift-right-click appends another waypoint without a 24-hour distance cap. Later legs are calculated only when needed.
- The selected unit shows its complete connected waypoint chain: the stored active leg is authoritative, while later display legs are cached advisory paths. Other locally controlled active orders retain subdued active-leg arrows after deselection. Both sides are locally controlled in this sandbox; multiplayer ownership and intelligence filtering remain deferred.
- With multiple selected units, right-click sends one stable-`UnitId` group-area intent; Shift-right-click appends per-unit waypoints. The authoritative expansion uses bounded target rings, temporary command-local stack slots, deterministic constrained-first assignment, and may return partial success. Selected formation descendants exclude HQs unless the HQ is explicitly selected.
- Right-clicking a hostile occupied hex submits an adjacent attack order. Eligible selected Infantry Battalions create or join the target's existing combat; HQs are rejected. Six active attackers, four active defenders, and four active attackers per direction are provisional limits, with excess eligible units held in deterministic reserve. One red arrow is batched per active attack axis.
- Each active engagement has one terrain-anchored `A#/D#` battle marker. Clicking it opens a retained client-local details panel with active/reserve participants, recorded origin directions, Strength, Organisation, formation labels, progress, and completion/advance results. Marker and panel input is consumed before map commands.
- Press `H` to clear the remaining plan without changing the unit's authoritative hex.
- The contextual order strip also offers an enabled single-unit `[HALT]` control and visibly disabled group movement.
- Left click retains the existing hex/unit-selection behavior and does not itself issue an order.

Simulation clock:

- The application starts paused at `1 January 1935, 00:00` with Speed 1 selected.
- The top-right strip shows the current date, 24-hour time, paused/running state, and selected speed level, plus clickable `[-] [Pause/Resume] [+]` and `1 2 3 4 5` controls.
- `Space`: pause or resume. `Minus`: decrease selected speed. `Plus`/`Equals`: increase selected speed. `1` through `5`: select Speed 1 through Speed 5.
- The provisional speeds advance `1, 4, 12, 32, and 96` authoritative ticks per real second; with a 15-minute tick this is `15 minutes, 1 hour, 3 hours, 8 hours, and 24 hours` of in-game time per real second.
- Changing speed while paused does not resume time. Speed does not wrap below Speed 1 or above Speed 5.
- Authoritative time advances only in whole 15-minute ticks; frame delta is never passed into the simulation. A per-frame cap limits catch-up after a stall, and retained excess time is preserved for later frames (clamped only to prevent a permanent spiral).
- Advancing the clock processes active movement and only due active combats. Every fourth tick, reserves are validated/promoted and both sides apply simultaneous deterministic integer loss budgets. Two, three, and four-or-more active axes add provisional 10%, 20%, and 30% integer attack pressure. Routed defenders retreat one legal hex using every active attacker origin; afterward organised advance-eligible attackers enter the vacated target by primary axis, Organisation, Strength, then stable ID, never exceeding stack capacity.
- Replace, append, and clear commands queue ahead of clock advancement. Paused time accepts plan changes but processes no movement progress.
- Clicking the clock controls does not select the map beneath the UI.

Picking constructs a Bevy cursor ray, derives a small bounded coordinate corridor through the map's authoritative elevation range, and tests only those raised hexagonal top surfaces. Click selection performs one authoritative occupancy lookup for the picked coordinate. Box selection projects on-map unit positions only when a drag completes, so it does not scan units every frame. Movement and OOB queries are read-only; Bevy only displays their ordered results. These systems use no physics engine, per-tile or per-unit colliders, GPU readback, or picking plugin. Close the window normally, or press `Ctrl+C` in the terminal, to stop the application. A working graphical environment and graphics adapter are required.

### Run the map-generation placeholder

```bash
cargo run -p ech_mapgen
```

This runs the offline map-generation binary. It reports that Project Echelon GIS generation is not implemented and exits successfully; it does not create map data.

### Test only the authoritative core

```bash
cargo test -p ech_core
```

This runs the micro-coordinate and macro-partition tests without launching Bevy.

### Verify the whole workspace

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
```

These commands, in order:

1. Check Rust formatting without modifying files.
2. Type-check every workspace crate and target.
3. Run Clippy across all targets and fail on warnings.
4. Run all workspace tests.

### Test the pure-Rust simulation layer

```bash
cargo test -p ech_sim
```

This tests stable unit and formation identity, flat OOB validation and traversal, structural policy, placement validation, occupancy, deterministic iteration, the provisional scenario, terrain/elevation travel costs, reachable areas, route outcomes, horizon boundaries, and deterministic path ties without launching Bevy.

## Deliberately not implemented

The current slice does not include runtime OOB editing, operational-assignment mutation commands, command bonuses, attack movement, support attacks, frontline drawing, battle-plan automation, artillery, armour modelling, entrenchment, leaders, territory, fog of war, smooth interpolation, AI, alternating turns, zones of control, roads, railways, weather, objectives, supply, economics, technology, diplomacy, detailed equipment, naval or air systems, GIS ingestion, imported terrain, save files, physics, networking, final artwork, or final public branding.
